//! How a marble answers its player. Steering is a force through its middle; the road's friction
//! makes it roll, so it answers like a heavy ball rather than a cursor. A gentle drag gives it a
//! top speed. Holding the button brakes and winds up; letting go bursts it the way the player is
//! steering (or the way it is rolling). In the air steering is weak and the button does nothing.

use box3d_rust::body::{
    body_apply_force_to_center, body_get_angular_velocity, body_set_angular_velocity,
    body_set_linear_velocity,
};
use glam::{Vec2, Vec3};

use crate::course::{Surface, MARBLE_R};
use crate::fuse;
use crate::gremlin::GRIP;
use crate::physics::{bv, gv, GRAVITY, MARBLE_KG};
use crate::power::{self, Power};
use crate::sim::{Command, Event, Sim, DT};
use crate::steel::{CLING, PULL};

/// A full push speeds a rolling marble up by this, m/s².
const PUSH: f32 = 9.0;
/// The share of that in the air.
const AIR_PUSH: f32 = 0.3;
/// Drag on the ground, per second: with `PUSH`, a top speed of 7.5 m/s on the flat.
const DRAG: f32 = 1.2;
/// The same on a platform, which takes its marbles with it.
const CARRY: f32 = 5.0;
/// The share of its push and brake a marble has on glass.
const GLASS: f32 = 0.45;
/// The brake, m/s².
const BRAKE: f32 = 13.0;
/// Ticks of holding for a full burst, and the least that bursts at all.
pub const WIND_UP: u32 = 40;
const WIND_LEAST: u32 = 8;
/// A burst's added speed, m/s: at the least hold and at a full one.
const BURST: (f32, f32) = (1.5, 6.0);
/// Rolling, a solid ball's force moves 7/5 of its mass.
const ROLLING: f32 = 1.4;

impl Sim {
    /// The share of its push and brake a marble has where it is: little on grease, whose layer is
    /// to blame if it slides off with nobody else touching it.
    pub(crate) fn grip(&mut self, who: usize) -> f32 {
        if self.surface(who) == Surface::Glass {
            return GLASS;
        }
        let Some(by) = self.greased(self.marble(who).at.truncate()) else {
            return 1.0;
        };
        if !self.is_blamed(who) {
            self.blame(who, by);
        }
        GRIP
    }

    /// What the road under a marble does to it.
    pub(crate) fn surface(&self, who: usize) -> Surface {
        let road = self.course.and_then(|c| c.under(self.marble(who).at));
        road.map_or(Surface::Grip, |r| r.surface)
    }

    /// How fast the floor under a marble moves, and how firmly it takes the marble along.
    pub(crate) fn flow(&self, who: usize) -> (Vec2, f32) {
        let at = self.marble(who).at;
        let mut toys = self.course.iter().flat_map(|c| &c.toys);
        if let Some(flow) = toys.find_map(|t| t.carries(at, self.tick)) {
            return (flow, CARRY);
        }
        match self.surface(who) {
            Surface::Belt(flow) => (flow, DRAG),
            _ => (Vec2::ZERO, DRAG),
        }
    }

    /// Rolls a marble that has finished out of the way of the rest, to its place in a row behind
    /// the ring: the first two to the ends, the last to the middle.
    pub(crate) fn park(&mut self, who: usize) {
        let Some(course) = self.course.filter(|_| self.marbles.len() > 1) else {
            return self.brake(who);
        };
        let came = |i: usize| self.marbles[i].state.finished.map(|t| (t, i));
        let place = (0..self.marbles.len())
            .filter(|i| came(*i).is_some_and(|c| Some(c) < came(who)))
            .count();
        let out = 2.7 - (place / 2) as f32 * 0.77;
        let side = if place % 2 == 0 { -out } else { out };
        let to = course.ring.truncate() + Vec2::new(side, -1.55);
        let off = to - self.marble(who).at.truncate();
        let want = (off * 3.0).clamp_length_max(3.0);
        let push = (want - self.velocity(who).truncate()) * 5.0;
        if self.marbles[who].state.grounded {
            self.force(who, push.clamp_length_max(BRAKE) * ROLLING);
        }
    }

    /// Slows a marble, never past a stop.
    pub(crate) fn brake(&mut self, who: usize) {
        if !self.marbles[who].state.grounded {
            return;
        }
        let v = self.pace(who) - self.flow(who).0;
        let grip = self.grip(who);
        let slow = v.clamp_length_max(BRAKE * grip * DT) / DT;
        self.force(who, -slow * ROLLING);
    }

    /// What steel does to a marble it holds, in place of gravity: over a head it pulls as much
    /// harder as the marble's speed would throw it off.
    pub(crate) fn cling(&mut self, who: usize) {
        let Some(held) = self
            .held(who)
            .filter(|_| !self.marbles[who].state.falling())
        else {
            return;
        };
        let v = self.velocity(who);
        let away = v.dot(held.up).max(0.0);
        let turns = held.bend.max(0.0) * v.dot(held.along).powi(2);
        let a = Vec3::Z * GRAVITY - held.up * (PULL + CLING * away + turns);
        let body = self.marbles[who].body;
        body_apply_force_to_center(&mut self.world, body, bv(a * MARBLE_KG), true);
    }

    pub(crate) fn force(&mut self, who: usize, a: Vec2) {
        let f = bv(self.lie(who).lift(a) * MARBLE_KG);
        body_apply_force_to_center(&mut self.world, self.marbles[who].body, f, true);
    }

    pub(crate) fn drive(&mut self, who: usize, command: Command) {
        let power = self.power(who);
        let faster = if self.is_lit(who) { fuse::FASTER } else { 1.0 };
        let push = command.vector() * power.map_or(1.0, Power::push) * faster * self.wet(who);
        let s = &mut self.marbles[who].state;
        if !s.grounded {
            // A button held through the air keeps what it had wound up on the ground.
            if !command.button {
                s.wind = 0;
            }
            self.force(who, push * PUSH * AIR_PUSH);
            return;
        }
        if command.button {
            s.wind = (s.wind + 1).min(WIND_UP);
            self.brake(who);
            return;
        }
        let wind = std::mem::take(&mut s.wind);
        let v = self.pace(who);
        let grip = self.grip(who);
        let (flow, drag) = self.flow(who);
        self.force(who, (push * PUSH - (v - flow) * drag) * ROLLING * grip);
        let way = if push.length() > 0.2 { push } else { v };
        if wind >= WIND_LEAST && way.length() > 0.2 {
            let share = (wind - WIND_LEAST) as f32 / (WIND_UP - WIND_LEAST) as f32;
            let speed = BURST.0 + (BURST.1 - BURST.0) * share;
            self.marbles[who].state.burst = Some(self.tick);
            self.kick(who, way.normalize() * speed);
            if power == Some(Power::Rubber) {
                let up = self.velocity(who).with_z(power::HOP * (0.6 + 0.4 * share));
                body_set_linear_velocity(&mut self.world, self.marbles[who].body, bv(up));
            }
            self.events.push((who, Event::Burst(share)));
        }
    }

    /// Adds this velocity, rolling at the new speed at once, so the road takes none of it back.
    pub(crate) fn kick(&mut self, who: usize, add: Vec2) {
        let lie = self.lie(who);
        let add = lie.lift(add);
        let body = self.marbles[who].body;
        let v = self.velocity(who) + add;
        let w = gv(body_get_angular_velocity(&self.world, body)) + lie.up.cross(add) / MARBLE_R;
        body_set_linear_velocity(&mut self.world, body, bv(v));
        body_set_angular_velocity(&mut self.world, body, bv(w));
    }
}
