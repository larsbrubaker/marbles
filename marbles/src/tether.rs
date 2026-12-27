//! Tethered: everyone is on an elastic cord, neighbours in line, and they cross together or fall
//! together. The cord is slack until it is stretched, then pulls both ends in, up as well as
//! along, so a marble over the edge hangs there while the others hold. If one is lost all go back
//! to the last checkpoint any of them reached. A marble through the ring lets go.

use box3d_rust::body::body_apply_force_to_center;

use glam::Vec3;

use crate::course::{Course, MARBLE_R};
use crate::physics::{bv, MARBLE_KG};
use crate::sim::Sim;

/// How long a cord is before it pulls, how hard it does for each metre more, how it damps that,
/// and the most it ever pulls, in m/s².
pub const SLACK: f32 = 1.7;
const PULL: f32 = 26.0;
const DAMP: f32 = 3.0;
const MOST: f32 = 34.0;
/// The most on one cord.
const LONGEST: usize = 4;

/// How many are on the first cord.
fn first_cord(players: usize) -> usize {
    match players > LONGEST {
        true => players.div_ceil(2),
        false => players,
    }
}

impl Sim {
    /// `players` marbles on one cord at the start of this course.
    pub fn tied(course: &'static Course, players: usize) -> Sim {
        let mut sim = Sim::along(course, players);
        sim.tied = true;
        // Each cord's own in a row of their own.
        let first = first_cord(sim.players());
        for row in [0..first, first..sim.players()] {
            let (from, many) = (row.start, row.len());
            for i in row {
                let mut at = course.start(i - from, many);
                if from > 0 {
                    at.x = course.start(4, 8).x;
                }
                sim.place(i, at, Vec3::ZERO);
            }
        }
        sim
    }

    /// Whether a marble is still on the cord.
    fn holds_on(&self, who: usize) -> bool {
        self.tied && self.state(who).finished.is_none()
    }

    /// The marbles each piece of cord is between. More than four are on two cords, which share
    /// their luck: one so long would be all knots.
    pub fn cords(&self) -> Vec<[usize; 2]> {
        let players = self.players();
        let first = first_cord(players);
        let on = |from: usize, to: usize| -> Vec<usize> {
            (from..to).filter(|i| self.holds_on(*i)).collect()
        };
        [on(0, first), on(first, players)]
            .iter()
            .flat_map(|cord| cord.windows(2).map(|w| [w[0], w[1]]))
            .collect()
    }

    /// The cord's part of a tick.
    pub(crate) fn haul(&mut self) {
        for [a, b] in self.cords() {
            let off = self.marble(b).at - self.marble(a).at;
            let far = off.length();
            if far <= SLACK.max(MARBLE_R) {
                continue;
            }
            let way = off / far;
            let parting = (self.velocity(b) - self.velocity(a)).dot(way);
            let pull = ((far - SLACK) * PULL + parting * DAMP).clamp(0.0, MOST);
            for (who, way) in [(a, way), (b, -way)] {
                let body = self.marbles[who].body;
                let force = bv(way * pull * MARBLE_KG);
                body_apply_force_to_center(&mut self.world, body, force, true);
            }
        }
    }

    /// `who` fell: everyone on the cord with it goes back too.
    pub(crate) fn drag_down(&mut self, who: usize) {
        if !self.holds_on(who) {
            return;
        }
        let tick = self.tick;
        for other in (0..self.players()).filter(|o| *o != who) {
            if self.holds_on(other) {
                self.marbles[other].state.fell_at.get_or_insert(tick);
            }
        }
    }

    /// `who` reached a checkpoint, and so all on the cord have.
    pub(crate) fn share(&mut self, who: usize, checkpoint: usize) {
        if !self.holds_on(who) {
            return;
        }
        for other in 0..self.players() {
            if self.holds_on(other) {
                self.marbles[other].state.checkpoint = checkpoint;
            }
        }
    }
}
