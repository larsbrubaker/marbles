//! The best run a lone player has made of a course, rolling along beside them on the next one. It is
//! where their marble was ten times a second, so it holds whatever changes in how marbles roll, and
//! costs nothing to play back. Nothing in the simulation knows of it.

use gfg_toy::Ball;
use glam::{Quat, Vec3};

use crate::course::MARBLE_R;
use crate::mode::Mode;
use crate::run::{Session, Stage, HZ};

/// Ticks from one place to the next.
const EVERY: u32 = 6;
/// Further than any marble rolls between two: it fell, and was put back.
const JUMP: f32 = 3.5;
/// Ten minutes: a run longer than this leaves none.
const MOST: usize = 6000;
/// A letter each of three digits, for a place to the centimetre.
const FROM: u8 = b'!';
const BASE: i32 = 90;
const MIDDLE: i32 = BASE * BASE * BASE / 2;

/// Where a marble was, from its first push on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trail {
    /// Ticks from the first push to the finish.
    pub took: u32,
    at: Vec<Vec3>,
}

impl Trail {
    /// Where it was `ticks` after its first push; nothing once it had finished.
    pub fn at(&self, ticks: f32) -> Option<Vec3> {
        if ticks < 0.0 || ticks > self.took as f32 {
            return None;
        }
        let (i, share) = ((ticks / EVERY as f32) as usize, ticks / EVERY as f32 % 1.0);
        let get = |i: usize| self.at.get(i).or(self.at.last()).copied();
        let (b, c) = (get(i)?, get(i + 1)?);
        if b.distance(c) > JUMP {
            return Some(b);
        }
        // Round the bends rather than from corner to corner.
        let near = |p: Vec3, by: Vec3| if p.distance(by) > JUMP { by } else { p };
        let a = near(get(i.saturating_sub(1))?, b);
        let d = near(get(i + 2)?, c);
        let (t, t2, t3) = (share, share * share, share * share * share);
        let bend = b * 2.0
            + (c - a) * t
            + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
            + (b * 3.0 - a - c * 3.0 + d) * t3;
        Some(bend / 2.0)
    }

    /// Ticks until it was first this near to a place.
    fn reached(&self, place: Vec3, near: f32) -> Option<u32> {
        let i = self.at.iter().position(|at| at.distance(place) < near)?;
        Some(i as u32 * EVERY)
    }

    /// As text to keep: the time, then nine letters for each place.
    pub fn text(&self) -> String {
        let mut out = format!("{} ", self.took);
        for v in self.at.iter().flat_map(|at| at.to_array()) {
            let n = ((v * 100.0).round() as i32 + MIDDLE).clamp(0, 2 * MIDDLE - 1);
            for digit in [n / (BASE * BASE), n / BASE % BASE, n % BASE] {
                out.push((FROM + digit as u8) as char);
            }
        }
        out
    }

    /// What `text` wrote, if it is that.
    pub fn read(text: &str) -> Option<Trail> {
        let (took, rest) = text.split_once(' ')?;
        let took = took.parse().ok()?;
        let digit = |b: &u8| Some(i32::from(b.checked_sub(FROM)?)).filter(|d| *d < BASE);
        let mut numbers = Vec::new();
        for three in rest.as_bytes().chunks(3) {
            let [a, b, c] = three else { return None };
            let n = (digit(a)? * BASE + digit(b)?) * BASE + digit(c)?;
            numbers.push((n - MIDDLE) as f32 / 100.0);
        }
        let whole = numbers.len() % 3 == 0 && !numbers.is_empty() && numbers.len() <= MOST * 3;
        whole.then(|| Trail {
            took,
            at: numbers.chunks(3).map(Vec3::from_slice).collect(),
        })
    }
}

/// The ghost of one course, and what may become the next.
#[derive(Clone, Debug, Default)]
pub struct Ghost {
    /// The course they are of, and whether whoever keeps them (`marbles-web`) was asked for its.
    of: Option<Mode>,
    asked: bool,
    best: Option<Trail>,
    pub(crate) now: Trail,
    /// Where it is now, and how it has rolled.
    at: Option<Vec3>,
    turn: Quat,
    /// `best` is new, and nobody has kept it.
    fresh: bool,
}

impl Session {
    fn has_ghost(&self) -> bool {
        self.mode.is_race() && self.is_solo() && self.net.online.is_none()
    }

    /// The course whose ghost is wanted and has not been asked for: `give_ghost` answers.
    pub fn wants_ghost(&self) -> Option<Mode> {
        let known = self.ghost.asked && self.ghost.of == Some(self.mode);
        (self.has_ghost() && !known).then_some(self.mode)
    }

    pub fn give_ghost(&mut self, kept: Option<Trail>) {
        self.haunt_here();
        let g = &mut self.ghost;
        g.asked = true;
        let both = [g.best.take(), kept].into_iter().flatten();
        g.best = both.min_by_key(|t| t.took);
    }

    /// Leaves the ghost of another course behind.
    fn haunt_here(&mut self) {
        if self.ghost.of != Some(self.mode) {
            self.ghost = Ghost {
                of: Some(self.mode),
                ..Ghost::default()
            };
        }
    }

    /// A best run just made, once, for whoever keeps them.
    pub fn new_ghost(&mut self) -> Option<(Mode, &Trail)> {
        let fresh = std::mem::take(&mut self.ghost.fresh);
        let best = self.ghost.best.as_ref().filter(|_| fresh)?;
        Some((self.ghost.of?, best))
    }

    /// Writes down where a lone player is.
    pub(crate) fn trail(&mut self) {
        if !self.has_ghost() {
            return;
        }
        self.haunt_here();
        let state = self.sim.state(0);
        let at = self.sim.marble(0).at;
        let trail = &mut self.ghost.now;
        if state.started.is_none() {
            trail.at.clear();
            return;
        }
        let clock = state.clock();
        let due = trail.at.len() as u32 * EVERY;
        if state.finished.is_none() && clock >= due && trail.at.len() < MOST {
            trail.at.push(at);
        }
    }

    /// The run is in, in `took` ticks: the next is against it if it was the best.
    pub(crate) fn leave_ghost(&mut self, took: u32) {
        let at = self.sim.marble(0).at;
        let g = &mut self.ghost;
        let whole = !g.now.at.is_empty() && g.now.at.len() < MOST;
        if !self.mode.is_race() || !whole || g.best.as_ref().is_some_and(|b| b.took <= took) {
            return;
        }
        g.now.at.push(at);
        g.now.took = took;
        g.best = Some(std::mem::take(&mut g.now));
        g.at = None;
        g.fresh = true;
    }

    /// Seconds ahead of the ghost at the checkpoint just reached, if ahead at all.
    pub(crate) fn ahead(&self) -> Option<f32> {
        let state = self.sim.state(0);
        let best = self.ghost.best.as_ref().filter(|_| self.has_ghost())?;
        let gate = self.mode.course()?.checkpoints.get(state.checkpoint)?.at;
        let near = self.sim.marble(0).at.distance(gate) + 0.3;
        let then = best.reached(gate, near)?;
        let ahead = then as f32 - state.clock() as f32;
        (ahead > 0.1 * HZ as f32).then_some(ahead / HZ as f32)
    }

    /// Rolls the ghost to where it was at this time.
    pub(crate) fn haunt(&mut self) {
        let state = self.sim.state(0);
        let on = self.has_ghost() && self.stage == Stage::Play && state.started.is_some();
        let time = state.clock() as f32 - 1.0 + self.ticks.alpha() as f32;
        let g = &mut self.ghost;
        let best = g.best.as_ref().filter(|_| on);
        let now = best.and_then(|b| b.at(time.max(0.0)));
        if let (Some(was), Some(now)) = (g.at, now) {
            let by = now - was;
            if by.length() < JUMP {
                let round = Quat::from_scaled_axis(Vec3::Z.cross(by) / MARBLE_R);
                g.turn = (round * g.turn).normalize();
            }
        }
        g.at = now;
    }

    /// The ghost as a marble of pale glass, gone where it would be in the way of the player's own.
    pub(crate) fn ghost_ball(&self, floor: f32) -> Option<Ball> {
        let at = self.ghost.at?;
        let clear = ((at.distance(self.marble(0).at) - 1.6 * MARBLE_R) / MARBLE_R).clamp(0.0, 1.0);
        (clear > 0.02).then(|| Ball {
            at: at - Vec3::Z * MARBLE_R * (1.0 - clear),
            turn: self.ghost.turn,
            r: MARBLE_R * clear,
            color: gfg_scene::srgb(0xDDE8F2),
            glow: 0.22,
            pattern: 0.0,
            ground: self.sim.below(at).unwrap_or((at.with_z(floor), Vec3::Z)),
        })
    }
}
