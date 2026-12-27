//! Someone to play against when you are the only one here: a marble that hunts the nearest other,
//! winds up when it is close, and keeps off what is about to fall. It sees only the simulation
//! and answers with a command like any hand's, so a game with bots runs the same everywhere. It
//! errs as people do: it rolls a little slower than it could and can burst straight off the edge.

use std::f32::consts::FRAC_PI_3;

use glam::Vec2;

use crate::arena::{self, Tile};
use crate::sim::{Command, Sim};

/// How far off it starts to wind up, metres.
const NEAR: f32 = 3.2;
/// How hard it pushes when it is only chasing.
const CHASE: f32 = 0.72;

/// The floor that will stay a while.
struct Ground([bool; arena::CELLS]);

impl Ground {
    fn new(sim: &Sim) -> Ground {
        let mut stays = [false; arena::CELLS];
        for t in arena::tiles() {
            stays[t.cell()] = sim.tile_left(t) > 70;
        }
        Ground(stays)
    }

    fn holds(&self, at: Vec2) -> bool {
        arena::under(at).is_some_and(|t| self.0[t.cell()])
    }

    fn tiles(&self) -> impl Iterator<Item = Vec2> + '_ {
        let stay = arena::tiles().filter(|t| self.0[t.cell()]);
        stay.map(Tile::middle)
    }

    /// Whether the way from `at` holds. It may be leaving a bad tile: only what comes after counts.
    fn is_clear(&self, at: Vec2, to: Vec2) -> bool {
        let steps = (at.distance(to) / 0.4).ceil().max(1.0) as usize;
        let here = arena::under(at);
        (1..=steps)
            .map(|i| at.lerp(to, i as f32 / steps as f32))
            .all(|p| arena::under(p) == here || self.holds(p))
    }

    /// Where to run to: the tile nearest the middle, which falls last, with floor about it and on
    /// the way there; the nearest at all if there is no such way.
    fn haven(&self, at: Vec2) -> Vec2 {
        let cost = |p: Vec2| {
            let round = (0..6).map(|k| p + Vec2::from_angle(k as f32 * FRAC_PI_3) * arena::ACROSS);
            let holes = round.filter(|n| !self.holds(*n)).count();
            p.length() + 0.3 * p.distance(at) + 0.6 * holes as f32
        };
        let least = |all: Vec<(f32, Vec2)>| {
            let best = all.into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
            best.map(|(_, p)| p)
        };
        let clear = self.tiles().filter(|p| self.is_clear(at, *p));
        least(clear.map(|p| (cost(p), p)).collect())
            .or_else(|| least(self.tiles().map(|p| (p.distance(at), p)).collect()))
            .unwrap_or(Vec2::ZERO)
    }
}

pub fn command(sim: &Sim, who: usize) -> Command {
    let (at, v) = (sim.marble(who).at.truncate(), sim.velocity(who).truncate());
    let state = sim.state(who);
    if state.falling() {
        return Command::default();
    }
    // The floor where it will be shortly must be there, and stay a while.
    let ground = Ground::new(sim);
    let safe = |p: Vec2| ground.holds(p);
    let home = (ground.haven(at) - at).normalize_or_zero();
    if ![0.0, 0.25, 0.5].iter().all(|t| safe(at + v * *t)) {
        return Command::new(home, false);
    }
    let others = (0..sim.players()).filter(|o| *o != who && !sim.state(*o).falling());
    let place = |o: usize| (sim.marble(o).at + sim.velocity(o) * 0.25).truncate();
    let far = |o: &usize| place(*o).distance(at);
    let Some(prey) = others.min_by(|a, b| far(a).total_cmp(&far(b))) else {
        return Command::new(home * 0.5, false);
    };
    // A token nearer than anyone is worth having.
    if let Some(token) = sim.token().map(|t| t.tile.middle()) {
        if token.distance(at) < far(&prey).min(4.0) && ground.is_clear(at, token) {
            return Command::new((token - at).normalize_or_zero() * CHASE, false);
        }
    }
    // It goes round a hole, not into it after someone.
    if !ground.is_clear(at, place(prey).clamp_length_max(at.length().max(3.0))) {
        return Command::new(home * CHASE, false);
    }
    let way = (place(prey) - at).normalize_or_zero();
    let near = far(&prey) < NEAR;
    // Each winds up on its own beat and for its own while.
    let beat = (state.tick + who as u32 * 37) % 130 < 12;
    let full = 22 + (who as u32 % 4) * 5;
    let winding = state.wind > 0 && state.wind < full;
    if near && (winding || (state.wind == 0 && beat)) {
        return Command::new(way, true);
    }
    // Between bursts it chases, leaning toward the safest floor.
    let push = if state.wind > 0 {
        way
    } else {
        (way + home * at.length() * 0.12) * CHASE
    };
    Command::new(push, false)
}
